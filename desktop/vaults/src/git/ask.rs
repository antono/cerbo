//! What a remote may want to know before it lets us in: a user name and a
//! token, the passphrase of a key, or whether a host is the right one.

use cerbo_core::git::ssh::HostKey;
use cerbo_core::rpc::{
    CODE_AUTH_REQUIRED, CODE_SSH_HOST_UNKNOWN, CODE_SSH_PASSPHRASE_REQUIRED, GitAuth, SshAnswer,
};
use cerbo_services::daemon::RemoteAnswer;
use cerbo_services::{ServiceError, ServiceResult};
use cerbo_ui::widgets::{Check, Form};
use cerbo_ui::{AreaCx, Question};
use adw::prelude::*;
use relm4::tokio::sync::oneshot;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

thread_local! {
    /// The user name typed last, until the app closes. Never the token.
    static USERNAME: RefCell<String> = const { RefCell::new(String::new()) };
}

/// What goes on after the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Sync,
    #[allow(dead_code, reason = "for the dialogs that clone and fetch a vault")]
    Clone,
    #[allow(dead_code, reason = "for the dialogs that clone and fetch a vault")]
    Fetch,
}

impl Purpose {
    fn verb(self) -> &'static str {
        match self {
            Purpose::Sync => "Sync",
            Purpose::Clone => "Clone",
            Purpose::Fetch => "Fetch",
        }
    }

    fn noun(self) -> String {
        self.verb().to_lowercase()
    }
}

/// The question behind an error of the daemon.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    SignIn,
    Passphrase { key: String, wrong: bool },
    Host(HostKey),
}

fn asked(error: &ServiceError) -> Option<Asked> {
    let data = error.data.as_ref();
    match error.code.as_str() {
        CODE_AUTH_REQUIRED => Some(Asked::SignIn),
        CODE_SSH_PASSPHRASE_REQUIRED => Some(Asked::Passphrase {
            key: data?.get("key")?.as_str()?.into(),
            wrong: data?.get("wrong").and_then(serde_json::Value::as_bool).unwrap_or_default(),
        }),
        CODE_SSH_HOST_UNKNOWN => serde_json::from_value(data?.clone()).ok().map(Asked::Host),
        _ => None,
    }
}

/// Host and address of an http remote, without user name, password, query and
/// fragment. `None` for any other URL.
fn remote_label(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/').map_or((rest, ""), |(host, path)| (host, path));
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host).to_lowercase();
    if host.is_empty() {
        return None;
    }
    let shown = format!("{scheme}://{host}/{path}");
    Some((host, shown))
}

fn host_name(key: &HostKey) -> String {
    if key.port == 22 { key.host.clone() } else { format!("{}:{}", key.host, key.port) }
}

/// Show a form and wait for what was filled in; `None` when it was closed.
async fn filled<T: 'static>(cx: &AreaCx, form: &Form, read: impl Fn() -> T + 'static) -> Option<T> {
    let (tx, rx) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let answer = tx.clone();
    form.on_submit(move || {
        if let Some(tx) = answer.take() {
            let _ = tx.send(read());
        }
        async { Ok(()) }
    });
    form.dialog().connect_closed(move |_| drop(tx.take()));
    form.present(cx);
    rx.await.ok()
}

/// Ask for a user name and a token. `rejected`: the last ones were refused.
pub(crate) async fn sign_in(
    cx: &AreaCx,
    purpose: Purpose,
    url: Option<&str>,
    message: &str,
    rejected: bool,
) -> Option<GitAuth> {
    let remote = url.and_then(remote_label);
    let title = match &remote {
        Some((host, _)) => format!("Sign In to {host}"),
        None => "Sign In to the Remote".into(),
    };
    let form = Form::new("git-sign-in", &title, &format!("Sign In and _{}", purpose.verb()));
    let mut text = if rejected { "The server refused that user name and token.".to_owned() } else { message.into() };
    if let Some((_, address)) = &remote {
        text = format!("Remote: {address}\n{text}");
    }
    form.describe(&gtk::glib::markup_escape_text(&text));
    let username = adw::EntryRow::builder().name("git-sign-in-username").title("User Name").build();
    let token = adw::PasswordEntryRow::builder().name("git-sign-in-token").title("Personal Access Token").build();
    username.set_text(&USERNAME.with_borrow(Clone::clone));
    form.entry(&username, Check::filled);
    form.entry(&token, |t| if t.is_empty() { Check::Missing } else { Check::Fine });
    if !username.text().is_empty() {
        form.dialog().set_focus(Some(&token));
    }
    let note = format!("Stored in the system credential store once the {} works.", purpose.noun());
    form.group(&adw::PreferencesGroup::builder().description(note).build());
    let closing = token.clone();
    form.dialog().connect_closed(move |_| closing.set_text(""));
    filled(cx, &form, move || {
        let auth = GitAuth { username: username.text().trim().into(), token: token.text().into() };
        token.set_text("");
        USERNAME.replace(auth.username.clone());
        auth
    })
    .await
}

/// Ask for the passphrase of the key file `key`.
pub(crate) async fn passphrase(cx: &AreaCx, purpose: Purpose, key: &str, wrong: bool) -> Option<String> {
    let file = Path::new(key).file_name().map_or(key.into(), |f| f.to_string_lossy());
    let form =
        Form::new("ssh-passphrase", &format!("Unlock SSH Key {file}"), &format!("Unlock and _{}", purpose.verb()));
    let text = if wrong { format!("That passphrase was wrong.\nKey file: {key}") } else { format!("Key file: {key}") };
    form.describe(&gtk::glib::markup_escape_text(&text));
    let input = adw::PasswordEntryRow::builder().name("ssh-passphrase-input").title("Passphrase").build();
    form.entry(&input, |t| if t.is_empty() { Check::Missing } else { Check::Fine });
    form.group(
        &adw::PreferencesGroup::builder()
            .description(
                "Kept in memory until Cerbo’s background service stops, never written to disk. Loading the key into \
                 ssh-agent avoids this question.",
            )
            .build(),
    );
    let closing = input.clone();
    form.dialog().connect_closed(move |_| closing.set_text(""));
    filled(cx, &form, move || {
        let passphrase = input.text().to_string();
        input.set_text("");
        passphrase
    })
    .await
}

/// Ask whether this is the right host.
pub(crate) async fn trust_host(cx: &AreaCx, purpose: Purpose, key: &HostKey) -> bool {
    let fingerprint = gtk::Label::builder()
        .name("ssh-host-fingerprint")
        .label(&key.fingerprint)
        .css_classes(["monospace"])
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::Char)
        .build();
    let question = Question::new(
        "ssh-host",
        format!("New SSH Host {}", host_name(key)),
        format!("Trust and {}", purpose.verb()),
    )
    .body(format!(
        "Cerbo has not connected to this server before. Check that the fingerprint of its {} key matches the one \
         your forge publishes before you trust it. Trusting it adds the key to ~/.ssh/known_hosts. If the key later \
         changes, Cerbo refuses to connect.",
        key.key_type
    ))
    .extra(&fingerprint);
    cx.dialogs.ask(question).await
}

/// Run `call`, and again with each answer the remote asks for. `url` finds the
/// remote's address when it is needed. When the person cancels, the last error
/// is the result.
pub(crate) async fn with_answers<T>(
    cx: &AreaCx,
    purpose: Purpose,
    url: impl AsyncFn() -> Option<String>,
    call: impl AsyncFn(RemoteAnswer) -> ServiceResult<T>,
) -> ServiceResult<T> {
    let mut answer = RemoteAnswer::default();
    loop {
        let error = match call(answer.clone()).await {
            Ok(done) => return Ok(done),
            Err(error) => error,
        };
        match asked(&error) {
            None => return Err(error),
            Some(Asked::SignIn) => {
                let rejected = answer.auth.is_some();
                let address = url().await;
                let Some(auth) = sign_in(cx, purpose, address.as_deref(), &error.message, rejected).await else {
                    return Err(error);
                };
                answer = RemoteAnswer { auth: Some(auth), ssh: None };
            }
            Some(Asked::Passphrase { key, wrong }) => {
                let Some(typed) = passphrase(cx, purpose, &key, wrong).await else { return Err(error) };
                answer.ssh = Some(SshAnswer { passphrase: Some(typed), trust_host: None });
            }
            Some(Asked::Host(key)) => {
                if !trust_host(cx, purpose, &key).await {
                    return Err(error);
                }
                answer.ssh = Some(SshAnswer { passphrase: None, trust_host: Some(key.fingerprint) });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_address_is_shown_without_what_is_secret_in_it() {
        let label = |url: &str| remote_label(url);
        let both = |host: &str, shown: &str| Some((host.to_owned(), shown.to_owned()));
        assert_eq!(
            label("https://ann:t137@Forge.example:8443/u/notes.git?token=t137#x"),
            both("forge.example:8443", "https://forge.example:8443/u/notes.git")
        );
        assert_eq!(label("http://127.0.0.1:137/n.git"), both("127.0.0.1:137", "http://127.0.0.1:137/n.git"));
        assert_eq!(label("https://forge.example"), both("forge.example", "https://forge.example/"));
        for other in ["git@forge.example:u/notes.git", "ssh://git@forge.example/n.git", "/srv/notes.git", "https://"] {
            assert_eq!(label(other), None, "{other}");
        }
    }

    #[test]
    fn each_error_of_a_remote_is_its_question() {
        let error = |code: &str, data| ServiceError { code: code.into(), message: "m".into(), data };
        assert_eq!(asked(&error(CODE_AUTH_REQUIRED, None)), Some(Asked::SignIn));
        let locked = error(CODE_SSH_PASSPHRASE_REQUIRED, Some(json!({ "key": "/k/id", "wrong": true })));
        assert_eq!(asked(&locked), Some(Asked::Passphrase { key: "/k/id".into(), wrong: true }));
        let key = json!({
            "host": "forge.example", "port": 2222, "key_type": "ssh-ed25519", "fingerprint": "SHA256:x", "key": "AAAA",
        });
        let Some(Asked::Host(host)) = asked(&error(CODE_SSH_HOST_UNKNOWN, Some(key))) else { panic!() };
        assert_eq!(host_name(&host), "forge.example:2222");
        assert_eq!(host_name(&HostKey { port: 22, ..host }), "forge.example");
        assert_eq!(asked(&error(CODE_SSH_HOST_UNKNOWN, Some(json!({ "host": 137 })))), None);
        assert_eq!(asked(&ServiceError::failed("the push was rejected")), None);
    }

    #[test]
    fn a_question_says_what_goes_on() {
        assert_eq!(Purpose::Sync.noun(), "sync");
        assert_eq!(Purpose::Clone.verb(), "Clone");
        assert_eq!(Purpose::Fetch.noun(), "fetch");
    }
}
