//! Deleting: an object and a view go to the trash, an empty folder is gone.

use cerbo_core::object;
use cerbo_core::tree;
use cerbo_core::view;
use cerbruno_shell::{Confirm, How, Shell};
use rune::Tx;

use crate::rows;
use crate::state::{self, Tree};
use crate::{temporary, trash, writes};

/// Ask, then delete the object. `id` is that of a row or of the object.
pub fn ask(s: &mut Shell, id: &str, tx: &mut Tx) {
    let row = s.get::<Tree>().row(id);
    let uuid = row.and_then(|r| r.item.uuid()).unwrap_or(id).to_owned();
    if s.objects().is_temporary(&uuid) {
        return temporary::ask_discard(s, &uuid, tx);
    }
    let Some(entry) = s.objects().entry(&uuid) else {
        return;
    };
    let kind = in_sentence(rows::type_name(entry));
    let title = s.objects().label(&uuid);
    let ask = Confirm {
        title: format!("Delete {kind}?"),
        text: format!("\"{title}\" goes to the trash, where you can restore it."),
        yes: "Delete".to_owned(),
        danger: true,
    };
    s.close_dialogs(tx);
    s.confirm(ask, move |s, tx| delete(s, uuid, tx));
}

/// "Canvas" is "canvas" within a sentence, "PDF" stays.
pub fn in_sentence(name: &str) -> String {
    if name.chars().all(|c| c.is_uppercase()) {
        name.to_owned()
    } else {
        name.to_lowercase()
    }
}

fn delete(s: &mut Shell, uuid: String, tx: &mut Tx) {
    if s.target().uuid() != Some(&uuid) {
        return delete_now(s, uuid);
    }
    // What is typed goes to the trash with the page. Nothing may be written
    // later, or the page would be back.
    s.doc_discard(tx);
    s.after_flush(move |s, _| delete_now(s, uuid), tx);
}

fn delete_now(s: &mut Shell, uuid: String) {
    let gone = uuid.clone();
    writes::write(
        s,
        move |vault| object::object_delete(&vault.ctx(), &uuid),
        move |s, done, tx| match done {
            Ok(()) => {
                if s.target().uuid() == Some(&gone) {
                    let next = state::first(s, &gone);
                    s.open(next, How::Replace, tx);
                }
                trash::count_soon(s, tx);
            }
            Err(e) => s.fail("Could not delete it", e),
        },
    );
}

/// The object on screen is no longer in the vault, by what another program
/// did: go on with the first page. What was typed in it stays on screen.
pub fn leave_deleted(s: &mut Shell, tx: &mut Tx) {
    let Some(uuid) = s.target().uuid().map(str::to_owned) else {
        return;
    };
    let clean = s
        .doc()
        .is_none_or(|d| *d.state() == cerbruno_shell::DocState::Clean);
    if clean && s.objects().entry(&uuid).is_none() {
        let next = state::first(s, &uuid);
        s.open(next, How::Replace, tx);
    }
}

pub fn ask_view(s: &mut Shell, tx: &mut Tx) {
    let Some(open) = &s.get::<Tree>().view else {
        return;
    };
    let uuid = open.uuid.clone();
    let ask = Confirm {
        title: "Delete view?".to_owned(),
        text: format!(
            "\"{}\" goes to the trash. Its pages stay in the vault.",
            open.title
        ),
        yes: "Delete".to_owned(),
        danger: true,
    };
    s.close_dialogs(tx);
    s.confirm(ask, move |s, _| {
        writes::write(
            s,
            move |vault| view::view_delete(&vault.ctx(), &uuid),
            |s, done, tx| match done {
                Ok(()) => {
                    state::show_view(s, None, tx);
                    trash::count_soon(s, tx);
                }
                Err(e) => s.fail("Could not delete the view", e),
            },
        );
    });
}

/// Only an empty folder can be deleted, so there is nothing to ask.
pub fn folder(s: &mut Shell, path: &str) {
    let path = path.to_owned();
    writes::write(
        s,
        move |vault| tree::folder_delete(&vault.ctx(), &path),
        |s, done, _| {
            if let Err(e) = done {
                s.fail("Could not delete the folder", e);
            }
        },
    );
}
