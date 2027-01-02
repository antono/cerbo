//! The name and the email Cerbo puts on commits, asked for before the first
//! one.

use cerbo_core::git;
use cerbruno_shell::{Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx, col};
use rune_kit::{KitCx, TextInput};

use crate::ui;

const NAME: &str = "git-identity-name";
const EMAIL: &str = "git-identity-email";

/// Told whether commits have a name now.
type Done = Box<dyn FnOnce(&mut Shell, bool, &mut Tx)>;

#[derive(Default)]
pub struct Identity {
    /// Waits for the answer of the person, or for the look at the settings.
    waiting: Option<Done>,
    open: Option<Open>,
}

#[derive(Default)]
struct Open {
    /// "commit", "sync"; `None` when the person asked for the dialog.
    before: Option<&'static str>,
    name: TextEdit,
    email: TextEdit,
    saving: bool,
    error: String,
}

/// Go on with `done` when commits have a name, after asking for one if needed.
/// When that cannot be found out, git itself will say what is wrong.
pub fn ensure(
    s: &mut Shell,
    before: &'static str,
    done: impl FnOnce(&mut Shell, bool, &mut Tx) + 'static,
    tx: &mut Tx,
) {
    finish(s, false, tx);
    s.get_mut::<Identity>().waiting = Some(Box::new(done));
    s.spawn(
        Lane::Files,
        |b| git::current_identity(&b.dirs().config_dir).is_some(),
        move |s, known, tx| {
            if s.get::<Identity>().waiting.is_none() {
                return;
            }
            if known {
                finish(s, true, tx);
            } else {
                let open = Open {
                    before: Some(before),
                    ..Open::default()
                };
                show(s, open, tx);
            }
        },
    );
}

/// The command in the menu.
pub fn open(s: &mut Shell, tx: &mut Tx) {
    s.close_dialogs(tx);
    show(s, Open::default(), tx);
    s.spawn(
        Lane::Files,
        |b| git::current_identity(&b.dirs().config_dir),
        |s, known, _| {
            if let Some((name, email)) = known
                && let Some(open) = &mut s.get_mut::<Identity>().open
                && open.name.text_with_preedit().is_empty()
                && open.email.text_with_preedit().is_empty()
            {
                // The first field has the focus and keeps it.
                open.name.replace_text(name);
                open.email.replace_text(email);
            }
        },
    );
}

fn show(s: &mut Shell, open: Open, tx: &mut Tx) {
    // Two syncs started at once ask twice.
    if s.get_mut::<Identity>().open.replace(open).is_none() {
        s.modal(true);
    }
    tx.focus_when_shown(NAME, true);
}

fn finish(s: &mut Shell, saved: bool, tx: &mut Tx) {
    if s.get_mut::<Identity>().open.take().is_some() {
        s.modal(false);
    }
    if let Some(done) = s.get_mut::<Identity>().waiting.take() {
        done(s, saved, tx);
    }
}

pub fn close(s: &mut Shell, tx: &mut Tx) {
    finish(s, false, tx);
}

fn save(s: &mut Shell, _: &mut Tx) {
    let Some(open) = &mut s.get_mut::<Identity>().open else {
        return;
    };
    let Some((name, email)) = open.given() else {
        return;
    };
    open.saving = true;
    open.error.clear();
    s.spawn(
        Lane::Files,
        move |b| git::set_cerbo_identity(&b.dirs().config_dir, &name, &email),
        |s, saved, tx| match saved {
            Ok(()) => finish(s, true, tx),
            Err(e) => {
                if let Some(open) = &mut s.get_mut::<Identity>().open {
                    open.saving = false;
                    open.error = e.to_string();
                }
            }
        },
    );
}

impl Open {
    fn given(&self) -> Option<(String, String)> {
        let name = self.name.text_with_preedit().trim().to_owned();
        let email = self.email.text_with_preedit().trim().to_owned();
        (!self.saving && !name.is_empty() && is_email(&email)).then_some((name, email))
    }
}

fn is_email(text: &str) -> bool {
    let parts: Vec<&str> = text.split('@').collect();
    parts.len() == 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && !p.contains(char::is_whitespace))
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(open) = &s.get::<Identity>().open else {
        return;
    };
    let k = cx.kit();
    let why = match open.before {
        Some(before) => format!(
            "Before the {before}, give the name and email Cerbo puts on commits. Anyone who can \
             see the repository sees them."
        ),
        None => "The name and email Cerbo puts on commits. Git's own settings, where you have \
                 them, come first."
            .to_owned(),
    };
    let name = TextInput::new(&open.name)
        .autocorrect(false)
        .label("Name")
        .on_edit_opt(|s: &mut Shell| Some(&mut s.get_mut::<Identity>().open.as_mut()?.name))
        .on_submit(save);
    let email = TextInput::new(&open.email)
        .autocorrect(false)
        .label("Email")
        .on_edit_opt(|s: &mut Shell| Some(&mut s.get_mut::<Identity>().open.as_mut()?.email))
        .on_submit(save);
    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(ui::hint(&k, why))
        .child(ui::field(&k, "Name", NAME, name))
        .child(ui::field(&k, "Email", EMAIL, email));
    if !open.error.is_empty() {
        body = body.child(ui::error(&k, open.error.clone()));
    }
    let yes = open
        .before
        .map_or("Save".to_owned(), |before| format!("Save and {before}"));
    let buttons = [
        widgets::secondary("Cancel")
            .on_press(close)
            .build(&k)
            .key("git-identity-cancel"),
        widgets::primary(yes)
            .disabled(open.given().is_none())
            .on_press(save)
            .build(&k)
            .key("git-identity-save"),
    ];
    widgets::dialog("git-identity", "Git name and email")
        .child(body)
        .body_scrollable(true)
        .footer(widgets::footer(&k, "esc to cancel", buttons))
        .on_close_tx(close)
        .build(&k, layer);
}

#[cfg(test)]
mod tests {
    use super::is_email;

    #[test]
    fn an_email_has_one_at_and_no_space() {
        assert!(is_email("me@example.com"));
        for wrong in ["", "me", "@example.com", "me@", "a@b@c", "m e@example.com"] {
            assert!(!is_email(wrong), "{wrong}");
        }
    }
}
