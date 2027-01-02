//! The name and email of commits, asked for before the first one.

use cerbo_core::git;
use cerbruno_shell::{Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx};
use rune_kit::KitCx;

use crate::parts;

type Then = Box<dyn FnOnce(&mut Shell, &mut Tx)>;

#[derive(Default)]
pub(crate) struct Identity(Option<Open>);

struct Open {
    /// What waits for it: "migration".
    before: &'static str,
    /// What the button says: "Save and migrate".
    yes: &'static str,
    then: Then,
    name: TextEdit,
    email: TextEdit,
    error: Option<String>,
}

/// Run `then` once commits have an author. When the person cancels, `then`
/// never runs. An identity that cannot be looked up is the commit's to report.
pub(crate) fn ensure(
    s: &mut Shell,
    before: &'static str,
    yes: &'static str,
    then: impl FnOnce(&mut Shell, &mut Tx) + Send + 'static,
) {
    s.spawn(
        Lane::Files,
        |b| git::current_identity(&b.dirs().config_dir).is_some(),
        move |s, known, tx| {
            if known {
                return then(s, tx);
            }
            let open = Open {
                before,
                yes,
                then: Box::new(then),
                name: TextEdit::default(),
                email: TextEdit::default(),
                error: None,
            };
            if s.get_mut::<Identity>().0.replace(open).is_none() {
                s.modal(true);
            }
        },
    );
}

pub(crate) fn is_open(s: &Shell) -> bool {
    s.get::<Identity>().0.is_some()
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    if s.get_mut::<Identity>().0.take().is_some() {
        s.modal(false);
    }
}

fn open(s: &mut Shell) -> Option<&mut Open> {
    s.get_mut::<Identity>().0.as_mut()
}

fn ready(open: &Open) -> bool {
    !open.name.text_with_preedit().trim().is_empty() && open.email.text_with_preedit().contains('@')
}

fn save(s: &mut Shell, _: &mut Tx) {
    let Some(open) = open(s).filter(|open| ready(open)) else {
        return;
    };
    let (name, email) = (
        open.name.text_with_preedit().into_owned(),
        open.email.text_with_preedit().into_owned(),
    );
    s.spawn(
        Lane::Files,
        move |b| git::set_cerbo_identity(&b.dirs().config_dir, &name, &email),
        |s, saved, tx| {
            let identity = &mut s.get_mut::<Identity>().0;
            match saved {
                Ok(()) => {
                    if let Some(open) = identity.take() {
                        s.modal(false);
                        (open.then)(s, tx);
                    }
                }
                Err(e) => {
                    if let Some(open) = identity {
                        open.error = Some(e.to_string());
                    }
                }
            }
        },
    );
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(shown) = &s.get::<Identity>().0 else {
        return;
    };
    let k = cx.kit();
    let before = shown.before;
    let name = parts::input(&shown.name, "Name")
        .autofocus()
        .on_edit_opt(|s: &mut Shell| open(s).map(|i| &mut i.name))
        .on_submit(save)
        .build(&k)
        .key("vaults-identity-name");
    let email = parts::input(&shown.email, "Email")
        .on_edit_opt(|s: &mut Shell| open(s).map(|i| &mut i.email))
        .on_submit(save)
        .build(&k)
        .key("vaults-identity-email");
    let why = format!(
        "Before the {before}, give the name and email Cerbo puts on commits. Anyone who can see the repository sees them."
    );
    let body = [
        parts::hint(&k, why),
        parts::field(&k, "Name", name, None),
        parts::field(&k, "Email", email, None),
    ];
    let error = shown.error.as_ref().map(|e| parts::error(&k, e));
    let buttons = [
        parts::cancel(&k, false, close).key("vaults-identity-cancel"),
        widgets::primary(shown.yes)
            .disabled(!ready(shown))
            .on_press(save)
            .build(&k)
            .key("vaults-identity-save"),
    ];
    widgets::dialog("vaults-identity", "Git name and email")
        .child(parts::body(body.into_iter().chain(error)))
        .footer(widgets::footer(&k, "Esc to cancel", buttons))
        .body_scrollable(true)
        .on_close_tx(close)
        .build(&k, layer);
}
