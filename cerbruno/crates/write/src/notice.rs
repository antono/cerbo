//! The bar above a page that cannot be saved: why, and the ways out.

use cerbo_core::object::object_path;
use cerbo_core::trash;
use cerbruno_backend::{Lane, no_panic};
use cerbruno_shell::{Doc, DocState, Shell, Toast};
use rune::{El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use crate::Write;

/// The most lines one sees of a reason, such as an error with a long path in
/// it. The half one shows that there is more to scroll to.
const REASON_LINES: f32 = 4.5;

pub fn view(s: &Shell, doc: &Doc, k: &Kit) -> Option<El> {
    let button = |key: &str, label: &str, act: fn(&mut Shell, &mut Tx)| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .on_press(act)
            .build(k)
            .key(key.to_owned())
    };
    let (what, ways) = match doc.state() {
        // The dialog asks the same.
        DocState::ChangedOutside if s.dialog_open() => return None,
        DocState::ChangedOutside => (
            "This page changed elsewhere. Your text is not saved.".to_owned(),
            vec![
                button(
                    "write-load-theirs",
                    "Load the other version",
                    Shell::doc_take_theirs,
                ),
                button("write-keep-mine", "Keep mine", Shell::doc_keep_mine),
            ],
        ),
        DocState::Failed(_) if is_deleted(s, doc) => (
            "This page was deleted. Your text is not saved.".to_owned(),
            vec![
                button("write-restore", "Restore with my text", restore),
                button("write-copy", "Copy my text", copy),
                button("write-discard", "Discard changes", discard),
            ],
        ),
        DocState::Failed(e) => (
            format!("Not saved: {e}"),
            vec![
                button("write-retry", "Try again", Shell::doc_retry),
                button("write-discard", "Discard changes", discard),
            ],
        ),
        DocState::Clean | DocState::Edited | DocState::Saving => return None,
    };
    let say = |words: String| {
        let words = text(words).font(k.ty.text_small).color(k.c.text_base);
        words.wrap_anywhere().w_full()
    };
    // No tooltip with the whole reason: it would cover the buttons.
    let reason = col()
        .key("write-notice-reason")
        .w_full()
        .max_h(k.ty.text_small.line_height * REASON_LINES)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(say(what));
    let held = s.get::<Write>().held_back;
    let held = held.then(|| say("It stays open until you choose one of these.".to_owned()));
    let words = col().gap(2.0).child(reason).children(held);
    Some(
        row()
            .key("write-notice")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            // In a narrow page the buttons go below the words. How long those
            // are does not count, or they would push the buttons out.
            .flex_wrap()
            .fill(k.c.layer_03)
            .child(words.grow(1.0).flex_basis(200.0).min_w(0.0))
            .children(ways),
    )
}

fn is_deleted(s: &Shell, doc: &Doc) -> bool {
    s.objects().entry(doc.uuid()).is_none()
}

/// The open page cannot be saved because it is not in the vault any more. The
/// list of the objects may not know that yet.
pub fn is_gone(s: &Shell) -> bool {
    let failed = |doc: &&Doc| matches!(doc.state(), DocState::Failed(_));
    let (Some(doc), Some(vault)) = (s.doc().filter(failed), s.vault()) else {
        return false;
    };
    let uuid = doc.uuid();
    is_deleted(s, doc) || !object_path(&vault.ctx_for(uuid), uuid).exists()
}

/// Look again whether the page is still in the vault when a save failed, and
/// forget that somebody wanted to leave once the text is safe.
pub fn tick(s: &mut Shell) {
    let state = s.doc().map(Doc::state);
    let failed = matches!(state, Some(DocState::Failed(_)));
    let stuck = failed || state == Some(&DocState::ChangedOutside);
    let write = s.get_mut::<Write>();
    let new = failed && !write.failed;
    write.failed = failed;
    write.held_back &= stuck;
    if new {
        s.reload_objects();
    }
}

/// Somebody wants to leave, but the text would be lost: the bar says so.
pub fn hold_back(s: &mut Shell) {
    let state = s.doc().map(Doc::state);
    if matches!(state, Some(DocState::Failed(_) | DocState::ChangedOutside)) {
        s.get_mut::<Write>().held_back = true;
    }
}

/// Bring the page back from the trash and save the text in it. Should the page
/// there be another than the one that was typed in, the person is asked.
fn restore(s: &mut Shell, tx: &mut Tx) {
    s.after_hold(
        |s, _| {
            let Some(page) = s.doc().map(|d| d.uuid().to_owned()) else {
                return;
            };
            let uuid = page.clone();
            s.spawn_vault(
                Lane::Files,
                move |_, vault| {
                    no_panic(|| {
                        let ctx = vault.ctx();
                        // Somebody else may have brought it back.
                        if object_path(&ctx, &uuid).exists() {
                            return Ok(());
                        }
                        trash::restore(&ctx, &uuid).map(|_| ())
                    })
                },
                move |s, restored, tx| {
                    if let Err(e) = restored {
                        return s.fail("Could not restore the page", e);
                    }
                    s.reload_objects();
                    s.written(tx);
                    if s.doc().is_some_and(|d| d.uuid() == page) {
                        s.doc_retry(tx);
                    }
                },
            );
        },
        tx,
    );
}

fn copy(s: &mut Shell, tx: &mut Tx) {
    if let Some(doc) = s.doc() {
        tx.copy(doc.text());
        s.toast(Toast {
            title: "Copied the text of the page".into(),
            ..Toast::default()
        });
    }
}

fn discard(s: &mut Shell, tx: &mut Tx) {
    let deleted = s.doc().is_some_and(|d| is_deleted(s, d));
    s.doc_discard(tx);
    if deleted {
        // Whoever leaves deleted pages looks at this one again: nothing holds
        // it back any more.
        s.reload_objects();
    }
}
