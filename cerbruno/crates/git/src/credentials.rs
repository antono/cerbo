//! The tokens kept for git servers: which ones there are, and forgetting one.

use std::path::PathBuf;

use cerbo_core::CerboContext;
use cerbo_core::git::{
    self,
    credentials::{self, CredentialsOverview},
};
use cerbo_core::vault;
use cerbruno_shell::{Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, KitCx, TextInput};

use crate::ui;

#[derive(Default)]
pub struct Credentials {
    open: Option<Open>,
}

#[derive(Default)]
struct Open {
    /// `None` until it is read.
    known: Option<CredentialsOverview>,
    /// A vault has a remote, on a server that wants a token or elsewhere.
    has_remote: bool,
    host: TextEdit,
    busy: bool,
    message: String,
    error: String,
}

fn state(s: &mut Shell) -> Option<&mut Open> {
    s.get_mut::<Credentials>().open.as_mut()
}

pub fn open(s: &mut Shell, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.get_mut::<Credentials>().open = Some(Open::default());
    s.modal(true);
    // The store may ask the person to unlock it, so this can take long.
    s.spawn(
        Lane::Free,
        |b| look(b.dirs()),
        |s, known, _| {
            let Some(open) = state(s) else { return };
            match known {
                Ok((known, has_remote)) => {
                    open.known = Some(known);
                    open.has_remote = has_remote;
                }
                Err(e) => open.error = e,
            }
        },
    );
}

/// The hosts, and whether any vault has a remote.
fn look(dirs: &CerboContext) -> Result<(CredentialsOverview, bool), String> {
    let vaults = vault::list_all_vaults(dirs)?;
    let vaults: Vec<(String, PathBuf)> = vaults.into_iter().map(|v| (v.name, v.path)).collect();
    let remote = |(_, root): &(String, PathBuf)| git::remote_url(root).ok().flatten();
    let has_remote = vaults.iter().any(|vault| remote(vault).is_some());
    let known = credentials::overview(&vaults, credentials::os_store());
    Ok((known, has_remote))
}

pub fn close(s: &mut Shell, _: &mut Tx) {
    if s.get_mut::<Credentials>().open.take().is_some() {
        s.modal(false);
    }
}

fn forget(s: &mut Shell, host: String) {
    let Some(open) = state(s) else { return };
    let host = host.trim().to_owned();
    if open.busy || host.is_empty() {
        return;
    }
    open.busy = true;
    open.error.clear();
    open.message.clear();
    s.spawn(
        Lane::Free,
        move |_| {
            let store = credentials::os_store()?;
            credentials::forget(store.as_ref(), &host).map_err(|e| e.to_string())
        },
        |s, forgot, _| {
            let Some(open) = state(s) else { return };
            open.busy = false;
            let (host, removed) = match forgot {
                Ok(forgot) => forgot,
                Err(e) => {
                    open.error = e;
                    return;
                }
            };
            let hosts = open.known.iter_mut().flat_map(|k| &mut k.hosts);
            for known in hosts.filter(|h| h.host == host) {
                known.stored = false;
            }
            open.host = TextEdit::default();
            let host = short(&host);
            open.message = if removed {
                format!("Forgot the credentials for {host}. The next push or fetch asks again.")
            } else {
                format!("No credentials were stored for {host}.")
            };
        },
    );
}

fn forget_typed(s: &mut Shell, _: &mut Tx) {
    let host = state(s).map(|open| open.host.text_with_preedit().into_owned());
    forget(s, host.unwrap_or_default());
}

/// `https://forge.example` as a person says it.
fn short(host: &str) -> &str {
    host.split_once("://").map_or(host, |(_, host)| host)
}

/// Why nothing can be kept, or that there is nothing.
fn note(known: &CredentialsOverview, has_remote: bool) -> Option<String> {
    match &known.error {
        _ if !known.available => {
            let why = known.error.as_ref().map(|e| format!(" ({e})"));
            Some(format!(
                "No credential store is available{}: tokens are used for one operation and not \
                 remembered.",
                why.unwrap_or_default()
            ))
        }
        Some(e) => Some(format!("The credential store could not be read: {e}")),
        None if !known.hosts.is_empty() => None,
        None if has_remote => Some("No vault has a remote that signs in with a token.".into()),
        None => Some("No vault has a remote yet.".into()),
    }
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Credentials>().open else {
        return;
    };
    let k = cx.kit();
    let mut body = col().w_full().gap(12.0).child(ui::hint(
        &k,
        "Tokens for git remotes live in the system credential store, one per host. Forget one to \
         sign in again, for example with a new token; the next push or fetch asks for it.",
    ));
    match &open.known {
        None if open.error.is_empty() => body = body.child(ui::hint(&k, "Loading…").key("loading")),
        None => {}
        Some(known) => {
            if !known.hosts.is_empty() {
                let hosts = known.hosts.iter();
                let rows = hosts.map(|h| host_row(&k, h, open.busy));
                body = body.child(
                    col()
                        .key("hosts")
                        .w_full()
                        .role("list")
                        .gap(4.0)
                        .children(rows),
                );
            }
            let note = note(known, open.has_remote);
            body = body.children(note.map(|note| ui::hint(&k, note).key("note")));
        }
    }
    let typed = TextInput::new(&open.host)
        .autocorrect(false)
        .label("Other host")
        .placeholder("forge.example")
        .width(None)
        .on_edit_opt(|s: &mut Shell| Some(&mut state(s)?.host))
        .on_submit(forget_typed)
        .build(&k)
        .key("git-credentials-host")
        .grow(1.0);
    let nothing = open.host.text_with_preedit().trim().is_empty();
    let button = ui::small("Forget")
        .disabled(open.busy || nothing)
        .on_press(forget_typed)
        .build(&k)
        .key("git-credentials-forget")
        .label("Forget the other host");
    body = body.child(
        col()
            .key("other")
            .w_full()
            .gap(4.0)
            .child(ui::label(&k, "Other host"))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(typed)
                    .child(button),
            ),
    );
    if !open.message.is_empty() {
        body = body.child(
            ui::plain(&k, open.message.clone())
                .role("status")
                .key("message"),
        );
    }
    if !open.error.is_empty() {
        body = body.child(ui::error(&k, open.error.clone()).key("error"));
    }
    let done = widgets::primary("Done")
        .on_press(close)
        .build(&k)
        .key("git-credentials-done");
    widgets::dialog("git-credentials", "Git credentials")
        .child(body)
        .body_scrollable(true)
        .footer(widgets::footer(&k, "esc to close", [done]))
        .on_close_tx(close)
        .build(&k, layer);
}

fn host_row(k: &Kit, host: &credentials::HostCredentials, busy: bool) -> El {
    let name = short(&host.host).to_owned();
    let kept = if host.stored {
        "Token stored"
    } else {
        "No token stored"
    };
    let whole = host.host.clone();
    let line = row()
        .key(format!("git-host-{name}"))
        .role("listitem")
        .label(name.clone())
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            ui::beside(k, col())
                .child(
                    text(name.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(host.vaults.join(", "))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(text(kept).font(k.ty.small).color(k.c.text_muted).nowrap())
        .child(
            ui::small("Forget")
                .disabled(busy || !host.stored)
                .on_press(move |s: &mut Shell, _: &mut Tx| forget(s, whole.clone()))
                .build(k)
                .key(format!("git-forget-{name}"))
                .label(format!("Forget {name}")),
        );
    ui::fold(k, line)
}
