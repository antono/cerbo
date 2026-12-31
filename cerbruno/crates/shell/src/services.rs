//! What features draw or ask for each other. Each has a working default until
//! the crate that owns it sets it in `init`, so a feature is testable alone.

use cerbo_core::rpc::{FileTexts, GitAuth, SshAnswer};
use rune::{Cx, El, Tx, col, text};
use rune_kit::{KitCx, Markdown};

use crate::{Act, Shell, message};

pub struct Services {
    /// `read`
    pub markdown: fn(&Shell, &MarkdownSpec, &mut Cx<Shell>) -> El,
    /// `read`
    pub diff: fn(&Shell, &DiffSpec, &mut Cx<Shell>) -> El,
    /// `git`
    pub sign_in: fn(&mut Shell, SignInAsk, SignInDone, &mut Tx),
    /// `vaults`: what the Agent tab shows until an agent is set up.
    pub agent_setup: fn(&Shell, &mut Cx<Shell>) -> El,
    /// `tree` and `git` each add theirs.
    pub quit_checks: Vec<QuitCheck>,
    /// `git`: the person chose to quit and everything is saved. Commits and then
    /// ends with `Tx::close_window`, or asks what to do when that failed.
    pub quit: Act,
}

/// Called once with the person's answer.
pub type SignInDone = Box<dyn FnOnce(&mut Shell, SignInAnswer, &mut Tx)>;

/// Something the person should know before the app quits.
#[derive(Clone, Copy)]
pub struct QuitCheck {
    pub applies: fn(&Shell) -> bool,
    pub view: fn(&Shell, &mut Cx<Shell>) -> El,
}

pub struct MarkdownSpec<'a> {
    /// Unique in the window.
    pub key: &'a str,
    pub text: &'a str,
    /// The object the text is from: its links and pictures start there.
    pub from: Option<&'a str>,
    /// Task boxes change the open page.
    pub tasks: bool,
}

pub struct DiffSpec<'a> {
    pub key: &'a str,
    pub files: &'a [FileTexts],
}

/// A question of a git server or an SSH key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInAsk {
    pub purpose: SignInPurpose,
    pub question: SignInQuestion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInPurpose {
    Sync,
    Fetch,
    Clone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInQuestion {
    Https {
        host: String,
        url: String,
        /// What the server said, when it refused the last answer.
        refused: Option<String>,
    },
    Passphrase {
        key_file: String,
        wrong: bool,
    },
    UnknownHost {
        host: String,
        port: u16,
        key_type: String,
        fingerprint: String,
    },
}

/// Holds secrets: it goes into the call and is dropped. `Debug` hides them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInAnswer {
    Https(GitAuth),
    Ssh(SshAnswer),
    Cancelled,
}

impl Default for Services {
    fn default() -> Services {
        Services {
            markdown: |_, spec, cx| {
                Markdown::new(spec.text.to_owned())
                    .key(spec.key.to_owned())
                    .build(&cx.kit())
            },
            diff: two_texts,
            sign_in: |s, _, done, tx| done(s, SignInAnswer::Cancelled, tx),
            agent_setup: |_, cx| message(&cx.kit(), "No agent is set up", ""),
            quit_checks: Vec::new(),
            quit: |_, tx| tx.close_window(),
        }
    }
}

fn two_texts(_: &Shell, spec: &DiffSpec, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let part = |title: String, body: &str| {
        col()
            .gap(4.0)
            .child(text(title).font(k.ty.ui_medium).color(k.c.text_base))
            .child(
                text(body.to_owned())
                    .font(k.ty.text_small)
                    .color(k.c.text_muted),
            )
    };
    col()
        .key(spec.key.to_owned())
        .w_full()
        .gap(16.0)
        .children(spec.files.iter().flat_map(|f| {
            [
                part(format!("{}, before", f.path), &f.before),
                part(format!("{}, after", f.path), &f.after),
            ]
        }))
}
