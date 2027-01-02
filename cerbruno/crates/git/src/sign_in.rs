//! Questions of a git server and of an SSH key, above every other dialog.
//! What the person types goes into the one call that asked and is dropped.

use std::path::Path;

use cerbo_core::rpc::{GitAuth, SshAnswer};
use cerbruno_shell::{
    Shell, SignInAnswer, SignInAsk, SignInDone, SignInPurpose, SignInQuestion, widgets,
};
use rune::{Cx, El, TextEdit, Tx, col};
use rune_kit::{KitCx, TextInput};

use crate::ui;

const USER: &str = "git-sign-in-user";
const SECRET: &str = "git-sign-in-secret";
const TRUST: &str = "git-sign-in-trust";

#[derive(Default)]
pub struct SignIn {
    open: Option<Open>,
    /// Typed last in this window, so that asking again keeps it.
    user: String,
}

struct Open {
    ask: SignInAsk,
    done: SignInDone,
    user: TextEdit,
    /// The token or the passphrase.
    secret: TextEdit,
}

/// [`cerbruno_shell::Services::sign_in`].
pub fn ask(s: &mut Shell, ask: SignInAsk, done: SignInDone, tx: &mut Tx) {
    answer(s, SignInAnswer::Cancelled, tx);
    let user = TextEdit::new(s.get::<SignIn>().user.clone());
    let first = match &ask.question {
        SignInQuestion::Https { .. } if user.text.is_empty() => USER,
        SignInQuestion::UnknownHost { .. } => TRUST,
        _ => SECRET,
    };
    s.get_mut::<SignIn>().open = Some(Open {
        ask,
        done,
        user,
        secret: TextEdit::default(),
    });
    s.modal(true);
    tx.focus_when_shown(first, true);
}

/// Whoever waits is told that the person does not want to.
pub fn cancel(s: &mut Shell, tx: &mut Tx) {
    answer(s, SignInAnswer::Cancelled, tx);
}

fn answer(s: &mut Shell, answer: SignInAnswer, tx: &mut Tx) {
    let Some(open) = s.get_mut::<SignIn>().open.take() else {
        return;
    };
    if let SignInAnswer::Https(auth) = &answer {
        s.get_mut::<SignIn>().user.clone_from(&auth.username);
    }
    s.modal(false);
    (open.done)(s, answer, tx);
}

impl Open {
    /// What the person has answered so far, when it is enough.
    fn given(&self) -> Option<SignInAnswer> {
        let secret = self.secret.text.to_string();
        match &self.ask.question {
            SignInQuestion::Https { .. } => {
                let username = self.user.text.trim().to_owned();
                let token = secret.trim().to_owned();
                (!username.is_empty() && !token.is_empty())
                    .then_some(SignInAnswer::Https(GitAuth { username, token }))
            }
            SignInQuestion::Passphrase { .. } => (!secret.is_empty()).then(|| {
                SignInAnswer::Ssh(SshAnswer {
                    passphrase: Some(secret),
                    ..SshAnswer::default()
                })
            }),
            SignInQuestion::UnknownHost { fingerprint, .. } => Some(SignInAnswer::Ssh(SshAnswer {
                trust_host: Some(fingerprint.clone()),
                ..SshAnswer::default()
            })),
        }
    }
}

fn submit(s: &mut Shell, tx: &mut Tx) {
    if let Some(given) = s.get::<SignIn>().open.as_ref().and_then(Open::given) {
        answer(s, given, tx);
    }
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<SignIn>().open else {
        return;
    };
    let k = cx.kit();
    let what = match open.ask.purpose {
        SignInPurpose::Sync => "sync",
        SignInPurpose::Fetch => "fetch",
        SignInPurpose::Clone => "clone",
    };
    let secret = |name: &str| {
        let input = TextInput::new(&open.secret)
            .autocorrect(false)
            .label(name)
            .secure()
            .on_edit_opt(|s: &mut Shell| Some(&mut s.get_mut::<SignIn>().open.as_mut()?.secret))
            .on_submit(submit);
        ui::field(&k, name, SECRET, input)
    };
    let (title, yes, body) = match &open.ask.question {
        SignInQuestion::Https { host, url, refused } => {
            let host = if host.is_empty() { "the remote" } else { host };
            let user = TextInput::new(&open.user)
                .autocorrect(false)
                .label("User name")
                .on_edit_opt(|s: &mut Shell| Some(&mut s.get_mut::<SignIn>().open.as_mut()?.user))
                .on_submit(|s: &mut Shell, tx| {
                    let open = s.get::<SignIn>().open.as_ref();
                    if open.is_some_and(|o| o.secret.text.is_empty()) {
                        tx.focus(SECRET, true);
                    } else {
                        submit(s, tx);
                    }
                });
            let mut body = col().w_full().gap(12.0);
            let url = shown_url(url);
            if !url.is_empty() {
                body = body.child(value(&k, "Remote", &url).key("remote"));
            }
            if let Some(said) = refused {
                let words = "The server refused that user name and token.";
                body = body.child(ui::error(&k, words).key("refused"));
                if !said.is_empty() {
                    body = body.child(ui::hint(&k, said.clone()).key("said"));
                }
            }
            let body = body
                .child(ui::field(&k, "User name", USER, user))
                .child(secret("Personal access token"))
                .child(ui::hint(
                    &k,
                    format!("Stored in the system credential store once the {what} works."),
                ));
            let title = format!("Sign in to {host}");
            (title, format!("Sign in and {what}"), body)
        }
        SignInQuestion::Passphrase { key_file, wrong } => {
            let name = Path::new(key_file).file_name();
            let name = name.map_or(key_file.clone().into(), |n| n.to_string_lossy());
            let mut body = col()
                .w_full()
                .gap(12.0)
                .child(value(&k, "Key file", key_file));
            if *wrong {
                let words = "That passphrase was wrong.";
                body = body.child(ui::error(&k, words).key("wrong"));
            }
            let body = body.child(secret("Passphrase")).child(ui::hint(
                &k,
                "Kept in memory until Cerbo's background service stops, never written to disk. \
                 Loading the key into ssh-agent avoids this question.",
            ));
            let title = format!("Unlock SSH key {name}");
            (title, format!("Unlock and {what}"), body)
        }
        SignInQuestion::UnknownHost {
            host,
            port,
            key_type,
            fingerprint,
        } => {
            let port = match port {
                22 => String::new(),
                port => format!(":{port}"),
            };
            let body = col()
                .w_full()
                .gap(12.0)
                .child(ui::plain(
                    &k,
                    "Cerbo has not connected to this server before. Check that the fingerprint \
                     matches the one your forge publishes before you trust it.",
                ))
                .child(value(
                    &k,
                    &format!("{key_type} key fingerprint"),
                    fingerprint,
                ))
                .child(ui::hint(
                    &k,
                    "Trusting it adds the key to ~/.ssh/known_hosts. If the key later changes, \
                     Cerbo refuses to connect.",
                ));
            let title = format!("New SSH host {host}{port}");
            (title, format!("Trust and {what}"), body)
        }
    };
    let go_on = if matches!(open.ask.question, SignInQuestion::UnknownHost { .. }) {
        TRUST
    } else {
        "git-sign-in-submit"
    };
    let buttons = [
        widgets::secondary("Cancel")
            .on_press(cancel)
            .build(&k)
            .key("git-sign-in-cancel"),
        widgets::primary(yes)
            .disabled(open.given().is_none())
            .on_press(submit)
            .build(&k)
            .key(go_on),
    ];
    widgets::dialog("git-sign-in", title)
        .child(body)
        .body_scrollable(true)
        .footer(widgets::footer(&k, "esc to cancel", buttons))
        .on_close_tx(cancel)
        .build(&k, layer);
}

fn value(k: &rune_kit::Kit, name: &str, value: &str) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(ui::label(k, name))
        .child(ui::mono(k, value))
}

/// An address without what may be secret in it: the user, a query, a fragment.
pub fn shown_url(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, String::new()),
    };
    let host = host.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{host}{path}")
}

/// `forge.example:3000` of an address.
pub fn host_of(url: &str) -> String {
    let url = shown_url(url);
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    rest.split('/').next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_shown_without_secrets() {
        let url = "https://me:secret@forge.example:3000/me/notes.git?token=137#top";
        assert_eq!(shown_url(url), "https://forge.example:3000/me/notes.git");
        assert_eq!(host_of(url), "forge.example:3000");
        assert_eq!(
            shown_url("https://a:b@forge.example"),
            "https://forge.example"
        );
        assert_eq!(host_of("/srv/notes.git"), "");
    }
}
