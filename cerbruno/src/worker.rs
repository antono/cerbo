//! One thread that does all file work, in the order it was asked, so the UI
//! thread never waits for a disk.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cerbo_core::tree::TreeNode;

use crate::vault::{Saved, Vault};

pub enum Request {
    Read(String),
    Save { uuid: String, text: String },
    Overwrite { uuid: String, text: String },
}

pub enum Reply {
    Vault(Result<(String, Vec<TreeNode>), String>),
    Read {
        uuid: String,
        text: Result<String, String>,
    },
    Saved {
        uuid: String,
        text: String,
        result: Result<Saved, String>,
    },
}

type Wake = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

pub struct Worker {
    requests: Sender<Request>,
    replies: Receiver<Reply>,
    wake: Wake,
}

impl Worker {
    /// Start the thread; its first reply is the vault with its tree.
    pub fn start(vault: Option<PathBuf>) -> Worker {
        let (requests, inbox) = channel();
        let (outbox, replies) = channel();
        let wake: Wake = Arc::default();
        let waker = wake.clone();
        std::thread::Builder::new()
            .name("vault".into())
            .spawn(move || {
                let send = |reply| {
                    let sent = outbox.send(reply).is_ok();
                    if let Some(wake) = waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        wake();
                    }
                    sent
                };
                let opened = Vault::open(vault).and_then(|v| Ok((v.tree()?, v)));
                let mut vault = match opened {
                    Ok((tree, vault)) => {
                        send(Reply::Vault(Ok((vault.name.clone(), tree))));
                        vault
                    }
                    Err(e) => {
                        send(Reply::Vault(Err(e)));
                        return;
                    }
                };
                for request in inbox {
                    let reply = match request {
                        Request::Read(uuid) => Reply::Read {
                            text: vault.read(&uuid),
                            uuid,
                        },
                        Request::Save { uuid, text } => Reply::Saved {
                            result: vault.save(&uuid, &text),
                            uuid,
                            text,
                        },
                        Request::Overwrite { uuid, text } => Reply::Saved {
                            result: vault.overwrite(&uuid, &text),
                            uuid,
                            text,
                        },
                    };
                    if !send(reply) {
                        return;
                    }
                }
            })
            .expect("the system can start a thread");
        Worker {
            requests,
            replies,
            wake,
        }
    }

    /// Call `wake` whenever a reply is ready.
    pub fn on_reply(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake);
    }

    pub fn send(&self, request: Request) {
        // The thread ends only when no vault opened, and then nothing can be asked.
        self.requests.send(request).ok();
    }

    pub fn try_reply(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    pub fn wait_reply(&self, limit: Duration) -> Option<Reply> {
        self.replies.recv_timeout(limit).ok()
    }
}
